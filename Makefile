.PHONY: run test bench docker

run:
	cargo run --release --locked -- run

test:
	cargo test --release --locked

bench:
	cargo run --release --locked -- bench --count 50000

docker:
	docker build -t yubi-bond-pricer .
	docker run --rm yubi-bond-pricer
